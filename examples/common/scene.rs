// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! The window with widgets, the graph and the other things that the examples draw.

use alloc::format;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::array;
use core::f32::consts::{PI, TAU};

use libm::{cosf, powf, sinf, sqrtf, truncf};
use nanovg::{
    Color, Context, GlyphPosition, HorizontalAlign, ImageFlags, ImageId, LineCap, LineJoin, Paint,
    TextRow, VerticalAlign, Winding,
};

/// x, y, width and height.
type Rect = [f32; 4];

const IMAGE_COUNT: usize = 12;

const ICON_SEARCH: &str = "\u{1f50d}";
const ICON_CIRCLED_CROSS: &str = "\u{2716}";
const ICON_CHEVRON_RIGHT: &str = "\u{e75e}";
const ICON_CHECK: &str = "\u{2713}";
const ICON_LOGIN: &str = "\u{e740}";
const ICON_TRASH: &str = "\u{e729}";

const LEFT: (HorizontalAlign, VerticalAlign) = (HorizontalAlign::Left, VerticalAlign::Middle);
const CENTER: (HorizontalAlign, VerticalAlign) = (HorizontalAlign::Center, VerticalAlign::Middle);
const RIGHT: (HorizontalAlign, VerticalAlign) = (HorizontalAlign::Right, VerticalAlign::Middle);

const fn black(alpha: u8) -> Color {
    Color::rgba(0, 0, 0, alpha)
}

const fn white(alpha: u8) -> Color {
    Color::rgba(255, 255, 255, alpha)
}

/// The pictures in the window with the scroll bar.
#[derive(Debug)]
pub struct Scene {
    images: [ImageId; IMAGE_COUNT],
}

impl Scene {
    /// `read` returns the contents of a file. Without the files, there are no icons, the pictures
    /// are waves, and `font` is the font of the text.
    pub fn new(
        context: &mut Context<'_>,
        read: impl Fn(&str) -> Option<Vec<u8>>,
        font: &[u8],
    ) -> Self {
        for (name, file) in [
            ("sans", "Roboto-Regular"),
            ("sans-bold", "Roboto-Bold"),
            ("icons", "entypo"),
            ("emoji", "NotoEmoji-Regular"),
        ] {
            let data = read(&format!("fonts/{file}.ttf"));
            let is_text = name.starts_with("sans");
            if let Some(data) = data.or_else(|| is_text.then(|| font.to_vec())) {
                // Text in a font that is missing is not drawn.
                let _ = context.create_font_mem(name, data);
            }
        }
        context.add_fallback_font("sans", "emoji");
        context.add_fallback_font("sans-bold", "emoji");

        let images = array::from_fn(|index| {
            let file = read(&format!("images/image{}.jpg", index + 1));
            let image = file.and_then(|file| {
                let result = context.create_image_mem(ImageFlags::empty(), &file);
                result.ok()
            });
            image.unwrap_or_else(|| waves(context, index))
        });
        Self { images }
    }

    /// Draws everything. `pointer` is the position that the eyes look at, and `is_large` makes the
    /// widgets twice as large.
    pub fn draw(
        &self,
        vg: &mut Context<'_>,
        [width, height]: [f32; 2],
        pointer: [f32; 2],
        time: f32,
        is_large: bool,
    ) {
        eyes(vg, [width - 250.0, 50.0, 150.0, 100.0], pointer, time);
        paragraph(vg, [width - 450.0, 50.0], 150.0, pointer);
        graph(vg, [0.0, height / 2.0, width, height / 2.0], time);
        color_wheel(vg, [width - 300.0, height - 300.0, 250.0, 250.0], time);
        lines(vg, [120.0, height - 50.0], 600.0, time);
        widths(vg, [10.0, 50.0], 30.0);
        caps(vg, [10.0, 300.0], 30.0);
        scissor(vg, [50.0, height - 80.0], time);

        vg.save();
        if is_large {
            vg.rotate(sinf(time * 0.3) * 5.0_f32.to_radians());
            vg.scale(2.0, 2.0);
        }

        window(vg, "Widgets `n Stuff", [50.0, 50.0, 300.0, 400.0]);
        let x = 60.0;
        search_box(vg, "Search", [x, 95.0, 280.0, 25.0]);
        drop_down(vg, "Effects", [x, 135.0, 280.0, 28.0]);

        label(vg, "Login", [x, 180.0], 20.0);
        edit_box(vg, "Email", [x, 205.0, 280.0, 28.0]);
        edit_box(vg, "Password", [x, 240.0, 280.0, 28.0]);
        check_box(vg, "Remember me", [x, 278.0], 28.0);
        button(
            vg,
            Some(ICON_LOGIN),
            "Sign in",
            [x + 138.0, 278.0, 140.0, 28.0],
            Some(Color::rgba(0, 96, 128, 255)),
        );

        label(vg, "Diameter", [x, 323.0], 20.0);
        number_box(vg, "123.00", "px", [x + 180.0, 348.0, 100.0, 28.0]);
        slider(vg, 0.4, [x, 348.0, 170.0, 28.0]);

        button(
            vg,
            Some(ICON_TRASH),
            "Delete",
            [x, 403.0, 160.0, 28.0],
            Some(Color::rgba(128, 16, 8, 255)),
        );
        button(vg, None, "Cancel", [x + 170.0, 403.0, 110.0, 28.0], None);

        thumbnails(vg, [365.0, 119.0, 160.0, 300.0], &self.images, time);
        vg.restore();
    }
}

/// Stands in for a photo.
fn waves(context: &mut Context<'_>, index: usize) -> ImageId {
    let index = index as f32;
    let (width, height) = if index % 2.0 == 0.0 {
        (96, 64)
    } else {
        (64, 96)
    };
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let (x, y) = (x as f32 * 0.1, y as f32 * 0.1);
            let wave = sinf(x + index) + sinf(y * 0.7 + sinf(x * 0.5) * 2.0);
            let hue = index / IMAGE_COUNT as f32 + wave * 0.05;
            let Color { r, g, b, .. } = Color::hsl(hue, 0.6, 0.5 + wave * 0.15);
            pixels.extend([r, g, b, 1.0].map(|channel| (channel * 255.0) as u8));
        }
    }
    context.create_image_rgba(width as u32, height as u32, ImageFlags::empty(), pixels)
}

fn window(vg: &mut Context<'_>, title: &str, [x, y, w, h]: Rect) {
    const RADIUS: f32 = 3.0;
    vg.save();

    vg.begin_path();
    vg.rounded_rect(x, y, w, h, RADIUS);
    vg.fill_color(Color::rgba(28, 30, 34, 192));
    vg.fill();

    let shadow = [x, y + 2.0, w, h];
    let shadow = Paint::box_gradient(shadow, RADIUS * 2.0, 10.0, black(128), black(0));
    vg.begin_path();
    vg.rect(x - 10.0, y - 10.0, w + 20.0, h + 30.0);
    vg.rounded_rect(x, y, w, h, RADIUS);
    vg.path_winding(Winding::HOLE);
    vg.fill_paint(shadow);
    vg.fill();

    let header = Paint::linear_gradient([x, y], [x, y + 15.0], white(8), black(16));
    vg.begin_path();
    vg.rounded_rect(x + 1.0, y + 1.0, w - 2.0, 30.0, RADIUS - 1.0);
    vg.fill_paint(header);
    vg.fill();
    vg.begin_path();
    vg.move_to(x + 0.5, y + 0.5 + 30.0);
    vg.line_to(x + 0.5 + w - 1.0, y + 0.5 + 30.0);
    vg.stroke_color(black(32));
    vg.stroke();

    vg.font_size(15.0);
    vg.font_face("sans-bold");
    vg.text_align(CENTER);
    vg.font_blur(2.0);
    vg.fill_color(black(128));
    vg.text(x + w / 2.0, y + 16.0 + 1.0, title);
    vg.font_blur(0.0);
    vg.fill_color(Color::rgba(220, 220, 220, 160));
    vg.text(x + w / 2.0, y + 16.0, title);

    vg.restore();
}

fn search_box(vg: &mut Context<'_>, text: &str, [x, y, w, h]: Rect) {
    let background = [x, y + 1.5, w, h];
    let background = Paint::box_gradient(background, h / 2.0, 5.0, black(16), black(92));
    vg.begin_path();
    vg.rounded_rect(x, y, w, h, h / 2.0 - 1.0);
    vg.fill_paint(background);
    vg.fill();

    vg.font_size(h * 1.3);
    vg.font_face("icons");
    vg.fill_color(white(64));
    vg.text_align(CENTER);
    vg.text(x + h * 0.55, y + h * 0.55, ICON_SEARCH);

    vg.font_size(17.0);
    vg.font_face("sans");
    vg.fill_color(white(32));
    vg.text_align(LEFT);
    vg.text(x + h * 1.05, y + h * 0.5, text);

    vg.font_size(h * 1.3);
    vg.font_face("icons");
    vg.fill_color(white(32));
    vg.text_align(CENTER);
    vg.text(x + w - h * 0.55, y + h * 0.55, ICON_CIRCLED_CROSS);
}

fn drop_down(vg: &mut Context<'_>, text: &str, rect: Rect) {
    let [x, y, w, h] = rect;
    raised(vg, rect, None, 16);

    vg.font_size(17.0);
    vg.font_face("sans");
    vg.fill_color(white(160));
    vg.text_align(LEFT);
    vg.text(x + h * 0.3, y + h * 0.5, text);

    vg.font_size(h * 1.3);
    vg.font_face("icons");
    vg.fill_color(white(64));
    vg.text_align(CENTER);
    vg.text(x + w - h * 0.5, y + h * 0.5, ICON_CHEVRON_RIGHT);
}

/// The surface of a button.
fn raised(vg: &mut Context<'_>, [x, y, w, h]: Rect, color: Option<Color>, contrast: u8) {
    const RADIUS: f32 = 4.0;
    let shine = Paint::linear_gradient([x, y], [x, y + h], white(contrast), black(contrast));
    vg.begin_path();
    vg.rounded_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, RADIUS - 1.0);
    if let Some(color) = color {
        vg.fill_color(color);
        vg.fill();
    }
    vg.fill_paint(shine);
    vg.fill();
    outline(vg, [x, y, w, h]);
}

fn outline(vg: &mut Context<'_>, [x, y, w, h]: Rect) {
    vg.begin_path();
    vg.rounded_rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 4.0 - 0.5);
    vg.stroke_color(black(48));
    vg.stroke();
}

fn label(vg: &mut Context<'_>, text: &str, [x, y]: [f32; 2], h: f32) {
    vg.font_size(15.0);
    vg.font_face("sans");
    vg.fill_color(white(128));
    vg.text_align(LEFT);
    vg.text(x, y + h * 0.5, text);
}

fn edit_box_base(vg: &mut Context<'_>, [x, y, w, h]: Rect) {
    let inner = [x + 1.0, y + 1.0 + 1.5, w - 2.0, h - 2.0];
    let gray = Color::rgba(32, 32, 32, 32);
    let background = Paint::box_gradient(inner, 3.0, 4.0, white(32), gray);
    vg.begin_path();
    vg.rounded_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, 4.0 - 1.0);
    vg.fill_paint(background);
    vg.fill();
    outline(vg, [x, y, w, h]);
}

fn edit_box(vg: &mut Context<'_>, text: &str, rect: Rect) {
    let [x, y, _, h] = rect;
    edit_box_base(vg, rect);

    vg.font_size(17.0);
    vg.font_face("sans");
    vg.fill_color(white(64));
    vg.text_align(LEFT);
    vg.text(x + h * 0.3, y + h * 0.5, text);
}

fn number_box(vg: &mut Context<'_>, text: &str, unit: &str, rect: Rect) {
    let [x, y, w, h] = rect;
    edit_box_base(vg, rect);

    let unit_width = vg.text_bounds(0.0, 0.0, unit).advance;
    vg.font_size(15.0);
    vg.font_face("sans");
    vg.fill_color(white(64));
    vg.text_align(RIGHT);
    vg.text(x + w - h * 0.3, y + h * 0.5, unit);

    vg.font_size(17.0);
    vg.fill_color(white(128));
    vg.text(x + w - unit_width - h * 0.5, y + h * 0.5, text);
}

fn check_box(vg: &mut Context<'_>, text: &str, [x, y]: [f32; 2], h: f32) {
    vg.font_size(15.0);
    vg.font_face("sans");
    vg.fill_color(white(160));
    vg.text_align(LEFT);
    vg.text(x + 28.0, y + h * 0.5, text);

    let top = y + truncf(h * 0.5) - 9.0;
    let area = [x + 1.0, top + 1.0, 18.0, 18.0];
    let background = Paint::box_gradient(area, 3.0, 3.0, black(32), black(92));
    vg.begin_path();
    vg.rounded_rect(x + 1.0, top, 18.0, 18.0, 3.0);
    vg.fill_paint(background);
    vg.fill();

    vg.font_size(33.0);
    vg.font_face("icons");
    vg.fill_color(white(128));
    vg.text_align(CENTER);
    vg.text(x + 9.0 + 2.0, y + h * 0.5, ICON_CHECK);
}

fn button(vg: &mut Context<'_>, icon: Option<&str>, text: &str, rect: Rect, color: Option<Color>) {
    let [x, y, w, h] = rect;
    raised(vg, rect, color, if color.is_some() { 32 } else { 16 });

    vg.font_size(17.0);
    vg.font_face("sans-bold");
    let text_width = vg.text_bounds(0.0, 0.0, text).advance;
    let mut icon_width = 0.0;
    if let Some(icon) = icon {
        vg.font_size(h * 1.3);
        vg.font_face("icons");
        icon_width = vg.text_bounds(0.0, 0.0, icon).advance + h * 0.15;
        vg.fill_color(white(96));
        vg.text_align(LEFT);
        let left = x + w * 0.5 - text_width * 0.5 - icon_width * 0.75;
        vg.text(left, y + h * 0.5, icon);
    }

    vg.font_size(17.0);
    vg.font_face("sans-bold");
    vg.text_align(LEFT);
    let left = x + w * 0.5 - text_width * 0.5 + icon_width * 0.25;
    vg.fill_color(black(160));
    vg.text(left, y + h * 0.5 - 1.0, text);
    vg.fill_color(white(160));
    vg.text(left, y + h * 0.5, text);
}

fn slider(vg: &mut Context<'_>, position: f32, [x, y, w, h]: Rect) {
    let cy = y + truncf(h * 0.5);
    let radius = truncf(h * 0.25);
    let cx = x + truncf(position * w);
    vg.save();

    let slot = [x, cy - 2.0 + 1.0, w, 4.0];
    let slot = Paint::box_gradient(slot, 2.0, 2.0, black(32), black(128));
    vg.begin_path();
    vg.rounded_rect(x, cy - 2.0, w, 4.0, 2.0);
    vg.fill_paint(slot);
    vg.fill();

    let center = [cx, cy + 1.0];
    let shadow = Paint::radial_gradient(center, radius - 3.0, radius + 3.0, black(64), black(0));
    let size = radius * 2.0 + 5.0 + 5.0;
    vg.begin_path();
    vg.rect(cx - radius - 5.0, cy - radius - 5.0, size, size + 3.0);
    vg.circle(cx, cy, radius);
    vg.path_winding(Winding::HOLE);
    vg.fill_paint(shadow);
    vg.fill();

    let knob = Paint::linear_gradient([x, cy - radius], [x, cy + radius], white(16), black(16));
    vg.begin_path();
    vg.circle(cx, cy, radius - 1.0);
    vg.fill_color(Color::rgba(40, 43, 48, 255));
    vg.fill();
    vg.fill_paint(knob);
    vg.fill();

    vg.begin_path();
    vg.circle(cx, cy, radius - 0.5);
    vg.stroke_color(black(92));
    vg.stroke();

    vg.restore();
}

fn eyes(vg: &mut Context<'_>, [x, y, w, h]: Rect, [pointer_x, pointer_y]: [f32; 2], time: f32) {
    let (ex, ey) = (w * 0.23, h * 0.5);
    let left = [x + ex, y + ey];
    let right = [x + w - ex, y + ey];
    let radius = ex.min(ey) * 0.5;
    let blink = 1.0 - powf(sinf(time * 0.5), 200.0) * 0.8;

    let (from, to) = ([x, y + h * 0.5], [x + w * 0.1, y + h]);
    let shadow = Paint::linear_gradient(from, to, black(32), black(16));
    vg.begin_path();
    for [cx, cy] in [left, right] {
        vg.ellipse(cx + 3.0, cy + 16.0, ex, ey);
    }
    vg.fill_paint(shadow);
    vg.fill();

    let light = Color::rgba(220, 220, 220, 255);
    let dark = Color::rgba(128, 128, 128, 255);
    let ball = Paint::linear_gradient([x, y + h * 0.25], to, light, dark);
    vg.begin_path();
    for [cx, cy] in [left, right] {
        vg.ellipse(cx, cy, ex, ey);
    }
    vg.fill_paint(ball);
    vg.fill();

    let dx = (pointer_x - right[0]) / (ex * 10.0);
    let dy = (pointer_y - right[1]) / (ey * 10.0);
    let distance = sqrtf(dx * dx + dy * dy).max(1.0);
    let (dx, dy) = (dx / distance * ex * 0.4, dy / distance * ey * 0.5);
    for [cx, cy] in [left, right] {
        let cy = cy + dy + ey * 0.25 * (1.0 - blink);
        vg.begin_path();
        vg.ellipse(cx + dx, cy, radius, radius * blink);
        vg.fill_color(Color::rgba(32, 32, 32, 255));
        vg.fill();
    }

    for [cx, cy] in [left, right] {
        let center = [cx - ex * 0.25, cy - ey * 0.5];
        let gloss = Paint::radial_gradient(center, ex * 0.1, ex * 0.75, white(128), white(0));
        vg.begin_path();
        vg.ellipse(cx, cy, ex, ey);
        vg.fill_paint(gloss);
        vg.fill();
    }
}

fn graph(vg: &mut Context<'_>, [x, y, w, h]: Rect, t: f32) {
    let samples = [
        t * 1.2345 + cosf(t * 0.33457) * 0.44,
        t * 0.68363 + cosf(t * 1.3) * 1.55,
        t * 1.1642 + cosf(t * 0.33457) * 1.24,
        t * 0.56345 + cosf(t * 1.63) * 0.14,
        t * 1.6245 + cosf(t * 0.254) * 0.3,
        t * 0.345 + cosf(t * 0.03) * 0.6,
    ];
    let dx = w / 5.0;
    let points: [[f32; 2]; 6] = array::from_fn(|index| {
        let height = (1.0 + sinf(samples[index])) * 0.5;
        [x + index as f32 * dx, y + h * height * 0.8]
    });
    let curve = |vg: &mut Context<'_>, offset: f32| {
        vg.begin_path();
        vg.move_to(points[0][0], points[0][1] + offset);
        for &[[x0, y0], [x1, y1]] in points.array_windows() {
            let (y0, y1) = (y0 + offset, y1 + offset);
            vg.bezier_to(x0 + dx * 0.5, y0, x1 - dx * 0.5, y1, x1, y1);
        }
    };
    let blue = |alpha| Color::rgba(0, 160, 192, alpha);

    curve(vg, 0.0);
    vg.line_to(x + w, y + h);
    vg.line_to(x, y + h);
    vg.fill_paint(Paint::linear_gradient(
        [x, y],
        [x, y + h],
        blue(0),
        blue(64),
    ));
    vg.fill();

    vg.stroke_width(3.0);
    curve(vg, 2.0);
    vg.stroke_color(black(32));
    vg.stroke();
    curve(vg, 0.0);
    vg.stroke_color(blue(255));
    vg.stroke();

    for [x, y] in points {
        let shadow = Paint::radial_gradient([x, y + 2.0], 3.0, 8.0, black(32), black(0));
        vg.begin_path();
        vg.rect(x - 10.0, y - 10.0 + 2.0, 20.0, 20.0);
        vg.fill_paint(shadow);
        vg.fill();
    }
    for (radius, color) in [(4.0, blue(255)), (2.0, Color::rgba(220, 220, 220, 255))] {
        vg.begin_path();
        for [x, y] in points {
            vg.circle(x, y, radius);
        }
        vg.fill_color(color);
        vg.fill();
    }
    vg.stroke_width(1.0);
}

/// Half of a ring that gets darker.
fn spinner(vg: &mut Context<'_>, [cx, cy]: [f32; 2], radius: f32, time: f32) {
    let (from, to) = (time * 6.0, PI + time * 6.0);
    let inner = radius * 0.75;
    vg.save();
    ring_part(vg, [cx, cy], [radius, inner], [from, to]);
    let [start, end] = middle(cx, cy, [radius, inner], [from, to]);
    vg.fill_paint(Paint::linear_gradient(start, end, black(0), black(128)));
    vg.fill();
    vg.restore();
}

fn ring_part(vg: &mut Context<'_>, [cx, cy]: [f32; 2], [r0, r1]: [f32; 2], [a0, a1]: [f32; 2]) {
    vg.begin_path();
    vg.arc(cx, cy, r0, a0, a1, Winding::Cw);
    vg.arc(cx, cy, r1, a1, a0, Winding::Ccw);
    vg.close_path();
}

/// The points in the middle of both ends of a part of a ring.
fn middle(cx: f32, cy: f32, [r0, r1]: [f32; 2], angles: [f32; 2]) -> [[f32; 2]; 2] {
    let radius = (r0 + r1) * 0.5;
    angles.map(|angle| [cx + cosf(angle) * radius, cy + sinf(angle) * radius])
}

fn thumbnails(vg: &mut Context<'_>, [x, y, w, h]: Rect, images: &[ImageId], time: f32) {
    const RADIUS: f32 = 3.0;
    const SIZE: f32 = 60.0;
    const ARROW: f32 = 30.5;
    let stack_height = (images.len() / 2) as f32 * (SIZE + 10.0) + 10.0;
    let scroll = (1.0 + cosf(time * 0.5)) * 0.5;
    let progress = (1.0 - cosf(time * 0.2)) * 0.5;
    let gray = |alpha| Color::rgba(200, 200, 200, alpha);
    vg.save();

    let shadow = [x, y + 4.0, w, h];
    let shadow = Paint::box_gradient(shadow, RADIUS * 2.0, 20.0, black(128), black(0));
    vg.begin_path();
    vg.rect(x - 10.0, y - 10.0, w + 20.0, h + 30.0);
    vg.rounded_rect(x, y, w, h, RADIUS);
    vg.path_winding(Winding::HOLE);
    vg.fill_paint(shadow);
    vg.fill();

    vg.begin_path();
    vg.rounded_rect(x, y, w, h, RADIUS);
    vg.move_to(x - 10.0, y + ARROW);
    vg.line_to(x + 1.0, y + ARROW - 11.0);
    vg.line_to(x + 1.0, y + ARROW + 11.0);
    vg.fill_color(gray(255));
    vg.fill();

    vg.save();
    vg.scissor(x, y, w, h);
    vg.translate(0.0, -(stack_height - h) * scroll);
    let step = 1.0 / (images.len() - 1) as f32;
    for (index, &image) in images.iter().enumerate() {
        let left = x + 10.0 + (index % 2) as f32 * (SIZE + 10.0);
        let top = y + 10.0 + (index / 2) as f32 * (SIZE + 10.0);
        let [width, height] = vg
            .image_size(image)
            .unwrap_or([1; 2])
            .map(|size| size as f32);
        // The shorter side fills the square.
        let scale = SIZE / width.min(height);
        let (width, height) = (width * scale, height * scale);
        let (offset_x, offset_y) = ((SIZE - width) * 0.5, (SIZE - height) * 0.5);

        let alpha = ((progress - index as f32 * step) / step).clamp(0.0, 1.0);
        if alpha < 1.0 {
            let center = [left + SIZE / 2.0, top + SIZE / 2.0];
            spinner(vg, center, SIZE * 0.25, time);
        }

        let (image_x, image_y) = (left + offset_x, top + offset_y);
        let paint = Paint::image_pattern(image_x, image_y, width, height, 0.0, image, alpha);
        vg.begin_path();
        vg.rounded_rect(left, top, SIZE, SIZE, 5.0);
        vg.fill_paint(paint);
        vg.fill();

        let shadow = [left - 1.0, top, SIZE + 2.0, SIZE + 2.0];
        let shadow = Paint::box_gradient(shadow, 5.0, 3.0, black(128), black(0));
        vg.begin_path();
        vg.rect(left - 5.0, top - 5.0, SIZE + 10.0, SIZE + 10.0);
        vg.rounded_rect(left, top, SIZE, SIZE, 6.0);
        vg.path_winding(Winding::HOLE);
        vg.fill_paint(shadow);
        vg.fill();

        vg.begin_path();
        vg.rounded_rect(left + 0.5, top + 0.5, SIZE - 1.0, SIZE - 1.0, 4.0 - 0.5);
        vg.stroke_width(1.0);
        vg.stroke_color(white(192));
        vg.stroke();
    }
    vg.restore();

    for (top, from, to) in [(y, y, y + 6.0), (y + h - 6.0, y + h, y + h - 6.0)] {
        vg.begin_path();
        vg.rect(x + 4.0, top, w - 8.0, 6.0);
        vg.fill_paint(Paint::linear_gradient(
            [x, from],
            [x, to],
            gray(255),
            gray(0),
        ));
        vg.fill();
    }

    let left = x + w - 12.0;
    let slot = [left + 1.0, y + 4.0 + 1.0, 8.0, h - 8.0];
    let slot = Paint::box_gradient(slot, 3.0, 4.0, black(32), black(92));
    vg.begin_path();
    vg.rounded_rect(left, y + 4.0, 8.0, h - 8.0, 3.0);
    vg.fill_paint(slot);
    vg.fill();

    let bar_height = (h / stack_height) * (h - 8.0);
    let top = y + 4.0 + (h - 8.0 - bar_height) * scroll;
    let light = Color::rgba(220, 220, 220, 255);
    let dark = Color::rgba(128, 128, 128, 255);
    let bar = [left - 1.0, top - 1.0, 8.0, bar_height];
    let bar = Paint::box_gradient(bar, 3.0, 4.0, light, dark);
    vg.begin_path();
    vg.rounded_rect(left + 1.0, top + 1.0, 8.0 - 2.0, bar_height - 2.0, 2.0);
    vg.fill_paint(bar);
    vg.fill();

    vg.restore();
}

fn color_wheel(vg: &mut Context<'_>, [x, y, w, h]: Rect, time: f32) {
    let hue = sinf(time * 0.12);
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    let outer = w.min(h) * 0.5 - 5.0;
    let inner = outer - 20.0;
    // Half a pixel, so that there are no gaps between the parts.
    let overlap = 0.5 / outer;
    vg.save();

    for part in 0..6 {
        let part = part as f32;
        let angles = [
            part / 6.0 * TAU - overlap,
            (part + 1.0) / 6.0 * TAU + overlap,
        ];
        ring_part(vg, [cx, cy], [inner, outer], angles);
        let [start, end] = middle(cx, cy, [inner, outer], angles);
        let [from, to] = angles.map(|angle| Color::hsla(angle / TAU, 1.0, 0.55, 255));
        vg.fill_paint(Paint::linear_gradient(start, end, from, to));
        vg.fill();
    }
    vg.begin_path();
    vg.circle(cx, cy, inner - 0.5);
    vg.circle(cx, cy, outer + 0.5);
    vg.stroke_color(black(64));
    vg.stroke_width(1.0);
    vg.stroke();

    vg.save();
    vg.translate(cx, cy);
    vg.rotate(hue * TAU);

    let width = outer - inner;
    vg.stroke_width(2.0);
    vg.begin_path();
    vg.rect(inner - 1.0, -3.0, width + 2.0, 6.0);
    vg.stroke_color(white(192));
    vg.stroke();
    let shadow = [inner - 3.0, -5.0, width + 6.0, 10.0];
    let shadow = Paint::box_gradient(shadow, 2.0, 4.0, black(128), black(0));
    vg.begin_path();
    vg.rect(
        inner - 2.0 - 10.0,
        -4.0 - 10.0,
        width + 4.0 + 20.0,
        8.0 + 20.0,
    );
    vg.rect(inner - 2.0, -4.0, width + 4.0, 8.0);
    vg.path_winding(Winding::HOLE);
    vg.fill_paint(shadow);
    vg.fill();

    let radius = inner - 6.0;
    let corner = |angle: f32| [cosf(angle) * radius, sinf(angle) * radius];
    let (a, b) = (corner(TAU / 3.0), corner(-TAU / 3.0));
    vg.begin_path();
    vg.move_to(radius, 0.0);
    vg.line_to(a[0], a[1]);
    vg.line_to(b[0], b[1]);
    vg.close_path();
    let color = Color::hsla(hue, 1.0, 0.5, 255);
    vg.fill_paint(Paint::linear_gradient([radius, 0.0], a, color, white(255)));
    vg.fill();
    let side = [(radius + a[0]) * 0.5, a[1] * 0.5];
    vg.fill_paint(Paint::linear_gradient(side, b, black(0), black(255)));
    vg.fill();
    vg.stroke_color(black(64));
    vg.stroke();

    let marker = [a[0] * 0.3, a[1] * 0.4];
    vg.stroke_width(2.0);
    vg.begin_path();
    vg.circle(marker[0], marker[1], 5.0);
    vg.stroke_color(white(192));
    vg.stroke();
    vg.begin_path();
    vg.rect(marker[0] - 20.0, marker[1] - 20.0, 40.0, 40.0);
    vg.circle(marker[0], marker[1], 7.0);
    vg.path_winding(Winding::HOLE);
    vg.fill_paint(Paint::radial_gradient(
        marker,
        7.0,
        9.0,
        black(64),
        black(0),
    ));
    vg.fill();

    vg.restore();
    vg.restore();
}

/// Every join with every cap.
fn lines(vg: &mut Context<'_>, [x, y]: [f32; 2], w: f32, time: f32) {
    const PADDING: f32 = 5.0;
    let size = w / 9.0 - PADDING * 2.0;
    let (sin, cos) = (sinf(time * 0.3), cosf(time * 0.3));
    let points = [
        [-size * 0.25 + cos * size * 0.5, sin * size * 0.5],
        [-size * 0.25, 0.0],
        [size * 0.25, 0.0],
        [size * 0.25 + cos * size * 0.5, -sin * size * 0.5],
    ];
    let line = |vg: &mut Context<'_>, x: f32, y: f32| {
        vg.begin_path();
        vg.move_to(x + points[0][0], y + points[0][1]);
        for [point_x, point_y] in &points[1..] {
            vg.line_to(x + point_x, y + point_y);
        }
        vg.stroke();
    };

    vg.save();
    for (row, cap) in [LineCap::Butt, LineCap::Round, LineCap::Square]
        .into_iter()
        .enumerate()
    {
        for (column, join) in [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel]
            .into_iter()
            .enumerate()
        {
            let x = x + size * 0.5 + (row * 3 + column) as f32 / 9.0 * w + PADDING;
            let y = y - size * 0.5 + PADDING;

            vg.line_cap(cap);
            vg.line_join(join);
            vg.stroke_width(size * 0.3);
            vg.stroke_color(black(160));
            line(vg, x, y);

            vg.line_cap(LineCap::Butt);
            vg.line_join(LineJoin::Bevel);
            vg.stroke_width(1.0);
            vg.stroke_color(Color::rgba(0, 192, 255, 255));
            line(vg, x, y);
        }
    }
    vg.restore();
}

/// Text in rows, with a caret at the pointer and a hint.
fn paragraph(
    vg: &mut Context<'_>,
    [x, mut y]: [f32; 2],
    width: f32,
    [pointer_x, pointer_y]: [f32; 2],
) {
    const TEXT: &str = "This is longer chunk of text.\n  \n  Would have used lorem ipsum but she    \
                        was busy jumping over the lazy dog with the fox and all the men who came to \
                        the aid of the party.\u{1f389}";
    const HINT: &str = "Hover your mouse over the text to see calculated caret position.";
    let yellow = Color::rgba(255, 192, 0, 255);
    vg.save();

    vg.font_size(15.0);
    vg.font_face("sans");
    vg.text_align(VerticalAlign::Top);
    let line_height = vg.text_metrics().line_height;

    let mut line = 0;
    let mut current = None;
    let mut rest = TEXT;
    let mut rows = [TextRow::default(); 3];
    // The rows come in small groups, so that a long text needs no memory.
    loop {
        let rows = vg.text_break_lines(rest, width, &mut rows);
        let Some(last) = rows.last() else {
            break;
        };
        rest = last.rest;
        for row in rows {
            line += 1;
            let is_hit =
                (x..x + width).contains(&pointer_x) && (y..y + line_height).contains(&pointer_y);
            vg.begin_path();
            vg.fill_color(white(if is_hit { 64 } else { 16 }));
            vg.rect(x + row.min_x, y, row.max_x - row.min_x, line_height);
            vg.fill();
            vg.fill_color(white(255));
            vg.text(x, y, row.text);

            if is_hit {
                let caret = caret(vg, [x, y], row, pointer_x);
                vg.begin_path();
                vg.fill_color(yellow);
                vg.rect(caret, y, 1.0, line_height);
                vg.fill();
                current = Some((line, y + line_height / 2.0));
            }
            y += line_height;
        }
    }

    if let Some((line, y)) = current {
        let (x, text) = (x - 10.0, line.to_string());
        vg.font_size(12.0);
        vg.text_align(RIGHT);
        let [left, top, right, bottom] = vg.text_bounds(x, y, &text).bounds;
        let (width, height) = (truncf(right - left) + 8.0, truncf(bottom - top) + 4.0);
        vg.begin_path();
        vg.fill_color(yellow);
        let radius = truncf(height / 2.0) - 1.0;
        vg.rounded_rect(truncf(left) - 4.0, truncf(top) - 2.0, width, height, radius);
        vg.fill();
        vg.fill_color(Color::rgba(32, 32, 32, 255));
        vg.text(x, y, &text);
    }

    y += 20.0;
    vg.font_size(11.0);
    vg.text_align(VerticalAlign::Top);
    vg.text_line_height(1.2);
    let [left, top, right, bottom] = vg.text_box_bounds(x, y, 150.0, HINT);

    // The hint makes room for the pointer.
    let dx = pointer_x.clamp(left, right.max(left)) - pointer_x;
    let dy = pointer_y.clamp(top, bottom.max(top)) - pointer_y;
    vg.global_alpha((sqrtf(dx * dx + dy * dy) / 30.0).min(1.0));

    vg.begin_path();
    vg.fill_color(Color::rgba(220, 220, 220, 255));
    let (width, height) = (truncf(right - left) + 4.0, truncf(bottom - top) + 4.0);
    vg.rounded_rect(left - 2.0, top - 2.0, width, height, 3.0);
    let tip = truncf((left + right) / 2.0);
    vg.move_to(tip, top - 10.0);
    vg.line_to(tip + 7.0, top + 1.0);
    vg.line_to(tip - 7.0, top + 1.0);
    vg.fill();
    vg.fill_color(black(220));
    vg.text_box(x, y, 150.0, HINT);

    vg.restore();
}

/// The place between two characters that is next to the pointer.
fn caret(vg: &mut Context<'_>, [x, y]: [f32; 2], row: &TextRow<'_>, pointer: f32) -> f32 {
    let end = x + row.width;
    let mut glyphs = [GlyphPosition::default(); 100];
    let glyphs = vg.text_glyph_positions(x, y, row.text, &mut glyphs);
    let mut caret = if pointer < x + row.width / 2.0 {
        x
    } else {
        end
    };
    let mut left = x;
    for (index, glyph) in glyphs.iter().enumerate() {
        let next = glyphs.get(index + 1).map_or(end, |next| next.x);
        let right = glyph.x * 0.3 + next * 0.7;
        if (left..right).contains(&pointer) {
            caret = glyph.x;
        }
        left = right;
    }
    caret
}

fn widths(vg: &mut Context<'_>, [x, y]: [f32; 2], w: f32) {
    vg.save();
    vg.stroke_color(black(255));
    for line in 0..20 {
        let line = line as f32;
        let y = y + line * 10.0;
        vg.stroke_width((line + 0.5) * 0.1);
        vg.begin_path();
        vg.move_to(x, y);
        vg.line_to(x + w, y + w * 0.3);
        vg.stroke();
    }
    vg.restore();
}

fn caps(vg: &mut Context<'_>, [x, y]: [f32; 2], w: f32) {
    const LINE_WIDTH: f32 = 8.0;
    vg.save();

    vg.fill_color(white(32));
    vg.begin_path();
    vg.rect(x - LINE_WIDTH / 2.0, y, w + LINE_WIDTH, 40.0);
    vg.fill();
    vg.begin_path();
    vg.rect(x, y, w, 40.0);
    vg.fill();

    vg.stroke_width(LINE_WIDTH);
    vg.stroke_color(black(255));
    let mut y = y + 5.0;
    for cap in [LineCap::Butt, LineCap::Round, LineCap::Square] {
        vg.line_cap(cap);
        vg.begin_path();
        vg.move_to(x, y);
        vg.line_to(x + w, y);
        vg.stroke();
        y += 10.0;
    }
    vg.restore();
}

fn scissor(vg: &mut Context<'_>, [x, y]: [f32; 2], time: f32) {
    vg.save();

    vg.translate(x, y);
    vg.rotate(5.0_f32.to_radians());
    vg.begin_path();
    vg.rect(-20.0, -20.0, 60.0, 40.0);
    vg.fill_color(Color::rgba(255, 0, 0, 255));
    vg.fill();
    vg.scissor(-20.0, -20.0, 60.0, 40.0);

    vg.translate(40.0, 0.0);
    vg.rotate(time);
    vg.save();
    vg.reset_scissor();
    vg.begin_path();
    vg.rect(-20.0, -10.0, 60.0, 30.0);
    vg.fill_color(Color::rgba(255, 128, 0, 64));
    vg.fill();
    vg.restore();

    vg.intersect_scissor(-20.0, -10.0, 60.0, 30.0);
    vg.begin_path();
    vg.rect(-20.0, -10.0, 60.0, 30.0);
    vg.fill_color(Color::rgba(255, 128, 0, 255));
    vg.fill();

    vg.restore();
}
