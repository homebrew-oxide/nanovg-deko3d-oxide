// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! The drawing functions.

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::PI;
use core::fmt;
use core::mem;
use core::ops::Range;

use fontstash::{Align, FontId, FontStash, Origin};
use libm::{acosf, atan2f, cosf, fabsf, sinf, tanf};

use crate::frame::{Call, ImageUpdate, Shape, Uniforms};
use crate::paint::Scissor;
use crate::path::{
    Command, Output, PathCache, Precision, StrokeStyle, Vertex, are_equal, normalize,
};
use crate::{
    Blend, BlendFactor, Color, CompositeOperation, Flags, Frame, ImageFlags, ImageFormat, ImageId,
    ImageInfo, LineCap, LineJoin, Paint, Transform, Winding,
};

/// The length of the control arms for a quarter of a circle.
const KAPPA90: f32 = 0.552_284_8;
/// [`Context::save`] does nothing when there are more.
#[doc(alias = "NVG_MAX_STATES")]
pub const MAX_STATES: usize = 32;
/// The width and height of the first image for glyphs.
pub(crate) const FIRST_FONT_IMAGE_SIZE: u32 = 512;
pub(crate) const MAX_FONT_IMAGE_SIZE: u32 = 2048;
pub(crate) const MAX_FONT_IMAGES: usize = 4;

/// Everything that [`Context::save`] stores.
#[derive(Clone, Copy, Debug)]
pub(crate) struct State {
    blend: Blend,
    is_smooth: bool,
    pub fill: Paint,
    stroke: Paint,
    stroke_width: f32,
    miter_limit: f32,
    line_join: LineJoin,
    line_cap: LineCap,
    alpha: f32,
    pub transform: Transform,
    scissor: Option<Scissor>,
    pub font_size: f32,
    pub letter_spacing: f32,
    pub line_height: f32,
    pub font_blur: f32,
    pub text_align: Align,
    pub font: Option<FontId>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            blend: CompositeOperation::SourceOver.into(),
            is_smooth: true,
            fill: Color::rgb(255, 255, 255).into(),
            stroke: Color::rgb(0, 0, 0).into(),
            stroke_width: 1.0,
            miter_limit: 10.0,
            line_join: LineJoin::Miter,
            line_cap: LineCap::Butt,
            alpha: 1.0,
            transform: Transform::IDENTITY,
            scissor: None,
            font_size: 16.0,
            letter_spacing: 0.0,
            line_height: 1.0,
            font_blur: 0.0,
            text_align: Align::default(),
            font: Some(FontId::default()),
        }
    }
}

/// Draws shapes and text.
///
/// Calls between [`begin_frame`](Self::begin_frame) and [`end_frame`](Self::end_frame) make a
/// [`Frame`], and a renderer draws it.
///
/// The functions work on a path, which starts empty with [`begin_path`](Self::begin_path), and on
/// a state with colors, the transform and more. [`save`](Self::save) and
/// [`restore`](Self::restore) store the state on a stack.
///
/// Coordinates go from the upper left corner to the right and down. Angles are in radians and go
/// clockwise on the screen. The fonts can borrow their data, and then `'f` is how long it lives.
#[doc(alias = "NVGcontext")]
#[derive(Clone, Debug)]
pub struct Context<'f> {
    flags: Flags,
    pub(crate) frame: Frame,
    /// What [`end_frame`](Self::end_frame) returned. Its memory is used again.
    finished: Frame,
    commands: Vec<Command>,
    /// The end of the path, before the transform.
    end: [f32; 2],
    path: PathCache,
    /// The contours of the last call that belong to the path.
    path_contours: Range<usize>,
    states: Vec<State>,
    pub(crate) pixel_ratio: f32,
    pub(crate) fonts: FontStash<'f>,
    /// The first one is the image that is used at the start of a frame.
    pub(crate) font_images: Vec<ImageId>,
    pub(crate) font_image: usize,
    images: BTreeMap<ImageId, ImageInfo>,
    next_image: u32,
}

impl Context<'_> {
    #[doc(alias("nvgCreateDk", "nvgCreateInternal"))]
    pub fn new(flags: Flags) -> Self {
        let size = FIRST_FONT_IMAGE_SIZE;
        let mut context = Self {
            flags,
            frame: Frame {
                flags,
                ..Frame::default()
            },
            finished: Frame::default(),
            commands: Vec::new(),
            end: [0.0; 2],
            path: PathCache::new(),
            path_contours: 0..0,
            states: vec![State::default()],
            pixel_ratio: 1.0,
            fonts: FontStash::new(size, size, Origin::TopLeft),
            font_images: Vec::new(),
            font_image: 0,
            images: BTreeMap::new(),
            next_image: 1,
        };
        let image = context.create_font_image(size, size);
        context.font_images.push(image);
        context
    }

    pub fn flags(&self) -> Flags {
        self.flags
    }

    /// Starts a frame with the default state.
    ///
    /// `width` and `height` are the size of the picture in the units of the coordinates.
    /// `pixel_ratio` is how many pixels a unit has, so that edges are sharp on any screen.
    #[doc(alias = "nvgBeginFrame")]
    pub fn begin_frame(&mut self, width: f32, height: f32, pixel_ratio: f32) {
        self.states.clear();
        self.states.push(State::default());
        self.path.precision = Precision::new(pixel_ratio);
        self.pixel_ratio = pixel_ratio;
        self.frame.view = [width, height];
    }

    /// Forgets what was drawn since the last frame. New images stay.
    #[doc(alias = "nvgCancelFrame")]
    pub fn cancel_frame(&mut self) {
        self.frame.clear_calls();
        self.path_contours = 0..0;
    }

    /// Returns what was drawn since the last frame. The renderer needs every frame, also the ones
    /// without a shape, because they can have images for later ones.
    #[doc(alias = "nvgEndFrame")]
    #[must_use = "a renderer has to draw the frame"]
    pub fn end_frame(&mut self) -> &Frame {
        self.flush_font_image();
        mem::swap(&mut self.frame, &mut self.finished);
        self.frame.clear_calls();
        self.frame.images.clear();
        self.frame.flags = self.flags;
        self.frame.view = self.finished.view;
        self.path_contours = 0..0;
        self.recycle_font_images();
        &self.finished
    }

    /// Puts the image with the latest glyphs first, and deletes smaller ones.
    fn recycle_font_images(&mut self) {
        if self.font_image == 0 {
            return;
        }
        let unused = self.font_images.split_off(self.font_image + 1);
        let current = self.font_images.remove(self.font_image);
        self.font_image = 0;
        let [width, height] = self.image_size(current).unwrap_or_default();
        let (mut kept, mut deleted) = mem::take(&mut self.font_images)
            .into_iter()
            .partition::<Vec<_>, _>(|&image| {
                let [other_width, other_height] = self.image_size(image).unwrap_or_default();
                other_width >= width && other_height >= height
            });
        deleted.extend(unused);
        for image in deleted {
            self.delete_image(image);
        }
        if !kept.is_empty() {
            // The one that was first is the last to be used again.
            kept.rotate_left(1);
        }
        self.font_images.push(current);
        self.font_images.extend(kept);
    }

    pub(crate) fn state(&self) -> &State {
        self.states.last().expect("there is always a state")
    }

    pub(crate) fn state_mut(&mut self) -> &mut State {
        self.states.last_mut().expect("there is always a state")
    }

    /// Stores the state for [`restore`](Self::restore). At most [`MAX_STATES`] are kept, with the
    /// current one.
    #[doc(alias = "nvgSave")]
    pub fn save(&mut self) {
        if self.states.len() < MAX_STATES {
            self.states.push(*self.state());
        }
    }

    /// Goes back to the last state that was stored, if there is one.
    #[doc(alias = "nvgRestore")]
    pub fn restore(&mut self) {
        if self.states.len() > 1 {
            self.states.pop();
        }
    }

    /// Goes back to the default state. The stored states stay.
    #[doc(alias = "nvgReset")]
    pub fn reset(&mut self) {
        *self.state_mut() = State::default();
    }

    /// How new shapes go together with the picture.
    #[doc(alias = "nvgGlobalCompositeOperation")]
    pub fn global_composite_operation(&mut self, operation: CompositeOperation) {
        self.state_mut().blend = operation.into();
    }

    /// Like [`global_composite_operation`](Self::global_composite_operation), with factors for the
    /// new color and for the one in the picture.
    #[doc(alias = "nvgGlobalCompositeBlendFunc")]
    pub fn global_composite_blend_func(&mut self, src: BlendFactor, dst: BlendFactor) {
        self.state_mut().blend = Blend::new(src, dst);
    }

    /// Uses other factors for the alpha.
    #[doc(alias = "nvgGlobalCompositeBlendFuncSeparate")]
    pub fn global_composite_blend_func_separate(&mut self, blend: Blend) {
        self.state_mut().blend = blend;
    }

    /// Whether shapes have smooth edges. Only with [`Flags::ANTIALIAS`].
    #[doc(alias = "nvgShapeAntiAlias")]
    pub fn shape_anti_alias(&mut self, is_enabled: bool) {
        self.state_mut().is_smooth = is_enabled;
    }

    #[doc(alias = "nvgStrokeColor")]
    pub fn stroke_color(&mut self, color: Color) {
        self.state_mut().stroke = color.into();
    }

    /// The paint is in the coordinates of the current transform.
    #[doc(alias = "nvgStrokePaint")]
    pub fn stroke_paint(&mut self, paint: Paint) {
        self.state_mut().stroke = self.transformed(paint);
    }

    #[doc(alias = "nvgFillColor")]
    pub fn fill_color(&mut self, color: Color) {
        self.state_mut().fill = color.into();
    }

    /// The paint is in the coordinates of the current transform.
    #[doc(alias = "nvgFillPaint")]
    pub fn fill_paint(&mut self, paint: Paint) {
        self.state_mut().fill = self.transformed(paint);
    }

    fn transformed(&self, paint: Paint) -> Paint {
        Paint {
            transform: paint.transform.multiply(self.state().transform),
            ..paint
        }
    }

    /// Limits how far pointed corners go. The limit is relative to the width of the stroke, and
    /// other corners are cut off.
    #[doc(alias = "nvgMiterLimit")]
    pub fn miter_limit(&mut self, limit: f32) {
        self.state_mut().miter_limit = limit;
    }

    #[doc(alias = "nvgStrokeWidth")]
    pub fn stroke_width(&mut self, width: f32) {
        self.state_mut().stroke_width = width;
    }

    #[doc(alias = "nvgLineCap")]
    pub fn line_cap(&mut self, cap: LineCap) {
        self.state_mut().line_cap = cap;
    }

    #[doc(alias = "nvgLineJoin")]
    pub fn line_join(&mut self, join: LineJoin) {
        self.state_mut().line_join = join;
    }

    /// Makes everything more transparent. 1 changes nothing.
    #[doc(alias = "nvgGlobalAlpha")]
    pub fn global_alpha(&mut self, alpha: f32) {
        self.state_mut().alpha = alpha;
    }

    #[doc(alias = "nvgResetTransform")]
    pub fn reset_transform(&mut self) {
        self.state_mut().transform = Transform::IDENTITY;
    }

    /// Does `transform` before the current one, so that it is in the coordinates of the drawing.
    #[doc(alias = "nvgTransform")]
    pub fn transform(&mut self, transform: Transform) {
        let state = self.state_mut();
        state.transform = state.transform.premultiply(transform);
    }

    #[doc(alias = "nvgTranslate")]
    pub fn translate(&mut self, x: f32, y: f32) {
        self.transform(Transform::translate(x, y));
    }

    #[doc(alias = "nvgRotate")]
    pub fn rotate(&mut self, angle: f32) {
        self.transform(Transform::rotate(angle));
    }

    #[doc(alias = "nvgSkewX")]
    pub fn skew_x(&mut self, angle: f32) {
        self.transform(Transform::skew_x(angle));
    }

    #[doc(alias = "nvgSkewY")]
    pub fn skew_y(&mut self, angle: f32) {
        self.transform(Transform::skew_y(angle));
    }

    #[doc(alias = "nvgScale")]
    pub fn scale(&mut self, x: f32, y: f32) {
        self.transform(Transform::scale(x, y));
    }

    #[doc(alias = "nvgCurrentTransform")]
    pub fn current_transform(&self) -> Transform {
        self.state().transform
    }

    /// Limits what is drawn to a rectangle. It turns with the current transform.
    #[doc(alias = "nvgScissor")]
    pub fn scissor(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let extent = [width.max(0.0) * 0.5, height.max(0.0) * 0.5];
        let middle = Transform::translate(x + extent[0], y + extent[1]);
        let state = self.state_mut();
        state.scissor = Some(Scissor {
            transform: middle.multiply(state.transform),
            extent,
        });
    }

    /// Limits what is drawn to the part of the rectangle that is in the current one, too.
    ///
    /// The result is always a rectangle. If the transform turned it in between, it is the largest
    /// that the old one fits in, in the direction of the new one.
    #[doc(alias = "nvgIntersectScissor")]
    pub fn intersect_scissor(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let state = self.state();
        let Some(Scissor { transform, extent }) = state.scissor else {
            return self.scissor(x, y, width, height);
        };
        let inverse = state.transform.inverse().unwrap_or_default();
        let Transform([a, b, c, d, middle_x, middle_y]) = transform.multiply(inverse);
        let half_width = extent[0] * fabsf(a) + extent[1] * fabsf(c);
        let half_height = extent[0] * fabsf(b) + extent[1] * fabsf(d);
        let (old_x, old_y) = (middle_x - half_width, middle_y - half_height);
        let left = old_x.max(x);
        let top = old_y.max(y);
        let right = (old_x + half_width * 2.0).min(x + width);
        let bottom = (old_y + half_height * 2.0).min(y + height);
        self.scissor(left, top, right - left, bottom - top);
    }

    #[doc(alias = "nvgResetScissor")]
    pub fn reset_scissor(&mut self) {
        self.state_mut().scissor = None;
    }

    /// Makes an image from pixels with red, green, blue and alpha, row after row from the top.
    ///
    /// # Panics
    ///
    /// If there are not four bytes for each pixel.
    #[doc(alias = "nvgCreateImageRGBA")]
    pub fn create_image_rgba(
        &mut self,
        width: u32,
        height: u32,
        flags: ImageFlags,
        pixels: impl Into<Vec<u8>>,
    ) -> ImageId {
        let info = ImageInfo {
            format: ImageFormat::Rgba,
            width,
            height,
            flags,
        };
        let id = self.create_image_from(info);
        self.update_image(id, pixels);
        id
    }

    /// Makes an image from the content of a file. [`stb_image`] knows the formats.
    #[doc(alias = "nvgCreateImageMem")]
    pub fn create_image_mem(
        &mut self,
        flags: ImageFlags,
        file: &[u8],
    ) -> Result<ImageId, stb_image::Error> {
        let image = stb_image::load(file)?;
        Ok(self.create_image_rgba(image.width, image.height, flags, image.pixels))
    }

    /// Makes an image from a file. Returns `None` if there is no such file, or no image in it.
    #[cfg(target_os = "horizon")]
    #[doc(alias = "nvgCreateImage")]
    pub fn create_image(&mut self, path: &str, flags: ImageFlags) -> Option<ImageId> {
        self.create_image_mem(flags, &nx::fs::read(path).ok()?).ok()
    }

    /// Replaces the pixels of an image. That does nothing if it was deleted. Calls of the same
    /// frame show the new pixels, too.
    ///
    /// # Panics
    ///
    /// If there are not four bytes for each pixel.
    #[doc(alias = "nvgUpdateImage")]
    pub fn update_image(&mut self, id: ImageId, pixels: impl Into<Vec<u8>>) {
        let Some(info) = self.images.get(&id) else {
            return;
        };
        let pixels = pixels.into();
        let size = info.width as usize * info.height as usize;
        assert_eq!(
            pixels.len(),
            size * info.format.bytes_per_pixel() as usize,
            "there must be four bytes for each pixel"
        );
        self.frame.images.push(ImageUpdate::Write {
            id,
            rows: 0..info.height,
            pixels,
        });
    }

    /// The width and the height. `None` if the image was deleted.
    #[doc(alias = "nvgImageSize")]
    pub fn image_size(&self, id: ImageId) -> Option<[u32; 2]> {
        let info = self.images.get(&id)?;
        Some([info.width, info.height])
    }

    /// Deletes an image. Calls of the same frame do not show it any more, so delete it after the
    /// frame that shows it last.
    #[doc(alias = "nvgDeleteImage")]
    pub fn delete_image(&mut self, id: ImageId) {
        if self.images.remove(&id).is_some() {
            self.frame.images.push(ImageUpdate::Delete { id });
        }
    }

    fn create_image_from(&mut self, info: ImageInfo) -> ImageId {
        let id = ImageId(self.next_image);
        self.next_image += 1;
        self.images.insert(id, info);
        self.frame.images.push(ImageUpdate::Create { id, info });
        id
    }

    pub(crate) fn create_font_image(&mut self, width: u32, height: u32) -> ImageId {
        self.create_image_from(ImageInfo {
            format: ImageFormat::Alpha,
            width,
            height,
            flags: ImageFlags::empty(),
        })
    }

    /// Starts with an empty path.
    #[doc(alias = "nvgBeginPath")]
    pub fn begin_path(&mut self) {
        self.commands.clear();
        self.path.clear();
        self.path_contours = 0..0;
    }

    fn append(&mut self, commands: &[Command]) {
        let transform = self.state().transform;
        let point = |[x, y]: [f32; 2]| transform.point(x, y);
        for &command in commands {
            self.commands.push(match command {
                Command::MoveTo(to) => {
                    self.end = to;
                    Command::MoveTo(point(to))
                }
                Command::LineTo(to) => {
                    self.end = to;
                    Command::LineTo(point(to))
                }
                Command::BezierTo(points) => {
                    self.end = points[2];
                    Command::BezierTo(points.map(point))
                }
                Command::Close | Command::Winding(_) => command,
            });
        }
    }

    /// Starts a new line at a point.
    #[doc(alias = "nvgMoveTo")]
    pub fn move_to(&mut self, x: f32, y: f32) {
        self.append(&[Command::MoveTo([x, y])]);
    }

    #[doc(alias = "nvgLineTo")]
    pub fn line_to(&mut self, x: f32, y: f32) {
        self.append(&[Command::LineTo([x, y])]);
    }

    /// Adds a cubic curve with two control points.
    #[doc(alias = "nvgBezierTo")]
    pub fn bezier_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) {
        self.append(&[Command::BezierTo([[c1x, c1y], [c2x, c2y], [x, y]])]);
    }

    /// Adds a quadratic curve with one control point.
    #[doc(alias = "nvgQuadTo")]
    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        const PART: f32 = 2.0 / 3.0;
        let [x0, y0] = self.end;
        self.append(&[Command::BezierTo([
            [x0 + PART * (cx - x0), y0 + PART * (cy - y0)],
            [x + PART * (cx - x), y + PART * (cy - y)],
            [x, y],
        ])]);
    }

    /// Adds an arc around the corner at the first point, on the way to the second one.
    #[doc(alias = "nvgArcTo")]
    pub fn arc_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, radius: f32) {
        if self.commands.is_empty() {
            return;
        }
        let [x0, y0] = self.end;
        let tolerance = self.path.precision.distance;
        if are_equal([x0, y0], [x1, y1], tolerance)
            || are_equal([x1, y1], [x2, y2], tolerance)
            || square_distance([x1, y1], [x0, y0], [x2, y2]) < tolerance * tolerance
            || radius < tolerance
        {
            return self.line_to(x1, y1);
        }

        // The circle that touches both lines.
        let (mut dx0, mut dy0) = (x0 - x1, y0 - y1);
        let (mut dx1, mut dy1) = (x2 - x1, y2 - y1);
        normalize(&mut dx0, &mut dy0);
        normalize(&mut dx1, &mut dy1);
        let angle = acosf(dx0 * dx1 + dy0 * dy1);
        let distance = radius / tanf(angle / 2.0);
        if distance > 10_000.0 {
            return self.line_to(x1, y1);
        }

        if dx1 * dy0 - dx0 * dy1 > 0.0 {
            let x = x1 + dx0 * distance + dy0 * radius;
            let y = y1 + dy0 * distance + -dx0 * radius;
            let (from, to) = (atan2f(dx0, -dy0), atan2f(-dx1, dy1));
            self.arc(x, y, radius, from, to, Winding::Cw);
        } else {
            let x = x1 + dx0 * distance + -dy0 * radius;
            let y = y1 + dy0 * distance + dx0 * radius;
            let (from, to) = (atan2f(-dx0, dy0), atan2f(dx1, -dy1));
            self.arc(x, y, radius, from, to, Winding::Ccw);
        }
    }

    /// Goes back to the start of the line.
    #[doc(alias = "nvgClosePath")]
    pub fn close_path(&mut self) {
        self.append(&[Command::Close]);
    }

    /// Makes the last line a solid shape or a hole.
    #[doc(alias = "nvgPathWinding")]
    pub fn path_winding(&mut self, winding: Winding) {
        self.append(&[Command::Winding(winding)]);
    }

    /// Adds a part of a circle, after a line from the end of the path if there is one.
    #[doc(alias = "nvgArc")]
    pub fn arc(&mut self, x: f32, y: f32, radius: f32, from: f32, to: f32, direction: Winding) {
        let mut angle = to - from;
        let sign = match direction {
            Winding::Cw => 1.0,
            Winding::Ccw => -1.0,
        };
        if fabsf(angle) >= PI * 2.0 {
            angle = PI * 2.0 * sign;
        } else {
            while angle * sign < 0.0 {
                angle += PI * 2.0 * sign;
            }
        }

        // One curve goes over 90 degrees at most.
        let divisions = ((fabsf(angle) / (PI * 0.5) + 0.5) as i32).clamp(1, 5);
        let half = angle / divisions as f32 / 2.0;
        let kappa = fabsf(4.0 / 3.0 * (1.0 - cosf(half)) / sinf(half)) * sign;

        let mut previous = [[0.0; 2]; 2];
        for division in 0..=divisions {
            let angle = from + angle * (division as f32 / divisions as f32);
            let (dx, dy) = (cosf(angle), sinf(angle));
            let at = [x + dx * radius, y + dy * radius];
            let tangent = [-dy * radius * kappa, dx * radius * kappa];
            self.append(&[if division > 0 {
                let [from, arm] = previous;
                Command::BezierTo([
                    [from[0] + arm[0], from[1] + arm[1]],
                    [at[0] - tangent[0], at[1] - tangent[1]],
                    at,
                ])
            } else if self.commands.is_empty() {
                Command::MoveTo(at)
            } else {
                Command::LineTo(at)
            }]);
            previous = [at, tangent];
        }
    }

    #[doc(alias = "nvgRect")]
    pub fn rect(&mut self, x: f32, y: f32, width: f32, height: f32) {
        self.append(&[
            Command::MoveTo([x, y]),
            Command::LineTo([x, y + height]),
            Command::LineTo([x + width, y + height]),
            Command::LineTo([x + width, y]),
            Command::Close,
        ]);
    }

    #[doc(alias = "nvgRoundedRect")]
    pub fn rounded_rect(&mut self, x: f32, y: f32, width: f32, height: f32, radius: f32) {
        self.rounded_rect_varying(x, y, width, height, [radius; 4]);
    }

    /// The radii are the ones of the corners at the upper left, upper right, lower right and lower
    /// left.
    #[doc(alias = "nvgRoundedRectVarying")]
    pub fn rounded_rect_varying(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radii: [f32; 4],
    ) {
        if radii.iter().all(|&radius| radius < 0.1) {
            return self.rect(x, y, width, height);
        }
        const ARM: f32 = 1.0 - KAPPA90;
        let sign = |value: f32| if value >= 0.0 { 1.0 } else { -1.0 };
        let [upper_left, upper_right, lower_right, lower_left] = radii.map(|radius| {
            [
                radius.min(fabsf(width) * 0.5) * sign(width),
                radius.min(fabsf(height) * 0.5) * sign(height),
            ]
        });
        let (right, bottom) = (x + width, y + height);
        self.append(&[
            Command::MoveTo([x, y + upper_left[1]]),
            Command::LineTo([x, bottom - lower_left[1]]),
            Command::BezierTo([
                [x, bottom - lower_left[1] * ARM],
                [x + lower_left[0] * ARM, bottom],
                [x + lower_left[0], bottom],
            ]),
            Command::LineTo([right - lower_right[0], bottom]),
            Command::BezierTo([
                [right - lower_right[0] * ARM, bottom],
                [right, bottom - lower_right[1] * ARM],
                [right, bottom - lower_right[1]],
            ]),
            Command::LineTo([right, y + upper_right[1]]),
            Command::BezierTo([
                [right, y + upper_right[1] * ARM],
                [right - upper_right[0] * ARM, y],
                [right - upper_right[0], y],
            ]),
            Command::LineTo([x + upper_left[0], y]),
            Command::BezierTo([
                [x + upper_left[0] * ARM, y],
                [x, y + upper_left[1] * ARM],
                [x, y + upper_left[1]],
            ]),
            Command::Close,
        ]);
    }

    #[doc(alias = "nvgEllipse")]
    pub fn ellipse(&mut self, x: f32, y: f32, radius_x: f32, radius_y: f32) {
        let (left, right) = (x - radius_x, x + radius_x);
        let (top, bottom) = (y - radius_y, y + radius_y);
        let (kx, ky) = (radius_x * KAPPA90, radius_y * KAPPA90);
        self.append(&[
            Command::MoveTo([left, y]),
            Command::BezierTo([[left, y + ky], [x - kx, bottom], [x, bottom]]),
            Command::BezierTo([[x + kx, bottom], [right, y + ky], [right, y]]),
            Command::BezierTo([[right, y - ky], [x + kx, top], [x, top]]),
            Command::BezierTo([[x - kx, top], [left, y - ky], [left, y]]),
            Command::Close,
        ]);
    }

    #[doc(alias = "nvgCircle")]
    pub fn circle(&mut self, x: f32, y: f32, radius: f32) {
        self.ellipse(x, y, radius, radius);
    }

    fn is_smooth(&self) -> bool {
        self.flags.contains(Flags::ANTIALIAS) && self.state().is_smooth
    }

    /// Fills the path.
    ///
    /// What is added to the path after this has no effect until the next
    /// [`begin_path`](Self::begin_path). The same is true for [`stroke`](Self::stroke).
    #[doc(alias = "nvgFill")]
    pub fn fill(&mut self) {
        self.path.flatten(&self.commands);
        if self.path.is_empty() {
            return;
        }
        let is_smooth = self.is_smooth();
        let Frame {
            vertices, contours, ..
        } = &mut self.frame;
        let first = contours.len();
        let is_convex = self
            .path
            .fill(is_smooth, &mut Output { vertices, contours });
        let contours = first..contours.len();
        self.path_contours = contours.clone();
        let shape = if is_convex {
            Shape::ConvexFill { contours }
        } else {
            let start = vertices.len() as u32;
            let [left, top, right, bottom] = self.path.bounds();
            vertices.extend(
                [[right, bottom], [right, top], [left, bottom], [left, top]]
                    .map(|[x, y]| Vertex::new(x, y, 0.5, 1.0)),
            );
            Shape::Fill {
                contours,
                bounds: start..start + 4,
            }
        };
        let state = self.state();
        let paint = state.fill.with_alpha(state.alpha);
        let uniforms = self.uniforms(&paint, self.path.precision.fringe);
        self.call(shape, uniforms, paint.image);
    }

    /// Draws a line along the path.
    ///
    /// The width is at most 200 pixels. Lines that are thinner than a pixel get more transparent
    /// instead.
    #[doc(alias = "nvgStroke")]
    pub fn stroke(&mut self) {
        self.path.flatten(&self.commands);
        if self.path.is_empty() {
            return;
        }
        let is_smooth = self.is_smooth();
        let fringe = self.path.precision.fringe;
        let state = self.states.last().expect("there is always a state");
        let mut paint = state.stroke;
        let mut width = (state.stroke_width * state.transform.average_scale()).clamp(0.0, 200.0);
        if width < fringe {
            // The covered area is proportional to the square.
            let alpha = (width / fringe).clamp(0.0, 1.0);
            paint = paint.with_alpha(alpha * alpha);
            width = fringe;
        }
        paint = paint.with_alpha(state.alpha);
        let style = StrokeStyle {
            width: width * 0.5,
            cap: state.line_cap,
            join: state.line_join,
            miter_limit: state.miter_limit,
        };
        let Frame {
            vertices, contours, ..
        } = &mut self.frame;
        let first = contours.len();
        self.path
            .stroke(&style, is_smooth, &mut Output { vertices, contours });
        let contours = first..contours.len();
        self.path_contours = contours.clone();
        let uniforms = self.uniforms(&paint, width);
        self.call(Shape::Stroke { contours }, uniforms, paint.image);
    }

    pub(crate) fn uniforms(&self, paint: &Paint, width: f32) -> Uniforms {
        let image = paint.image.and_then(|id| self.images.get(&id));
        let scissor = self.state().scissor.as_ref();
        Uniforms::new(paint, image, scissor, width, self.path.precision.fringe)
    }

    pub(crate) fn call(&mut self, shape: Shape, uniforms: Uniforms, image: Option<ImageId>) {
        let blend = self.state().blend;
        self.frame.calls.push(Call {
            shape,
            uniforms,
            image,
            blend,
        });
    }

    /// Draws triangles from the image with the glyphs.
    pub(crate) fn draw_glyphs(&mut self, vertices: Range<u32>) {
        if vertices.is_empty() {
            return;
        }
        let state = self.state();
        let paint = Paint {
            image: Some(self.font_images[self.font_image]),
            ..state.fill.with_alpha(state.alpha)
        };
        let uniforms = self.uniforms(&paint, 1.0).triangles();
        self.call(Shape::Triangles { vertices }, uniforms, paint.image);
    }

    /// Writes the vertices of the last fill or stroke, if it was with the current path.
    #[doc(alias = "nvgDebugDumpPathCache")]
    pub fn debug_dump_path_cache(&self, output: &mut impl fmt::Write) -> fmt::Result {
        let contours = &self.frame.contours[self.path_contours.clone()];
        writeln!(output, "Dumping {} cached paths", contours.len())?;
        for (index, contour) in contours.iter().enumerate() {
            writeln!(output, " - Path {index}")?;
            for (name, range) in [("fill", &contour.fill), ("stroke", &contour.stroke)] {
                if range.is_empty() {
                    continue;
                }
                writeln!(output, "   - {name}: {}", range.len())?;
                for vertex in &self.frame.vertices[range.start as usize..range.end as usize] {
                    writeln!(output, "{:.6}\t{:.6}", vertex.x, vertex.y)?;
                }
            }
        }
        Ok(())
    }
}

/// The square of the distance between a point and a line that ends at two points.
fn square_distance([x, y]: [f32; 2], [px, py]: [f32; 2], [qx, qy]: [f32; 2]) -> f32 {
    let (pqx, pqy) = (qx - px, qy - py);
    let square = pqx * pqx + pqy * pqy;
    let mut along = pqx * (x - px) + pqy * (y - py);
    if square > 0.0 {
        along /= square;
    }
    let along = along.clamp(0.0, 1.0);
    let (dx, dy) = (px + along * pqx - x, py + along * pqy - y);
    dx * dx + dy * dy
}
